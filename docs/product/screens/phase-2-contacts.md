# Customers (`/clientes`, `/clientes/{id}`)

Uses `phase-2-shared.md`. Criteria 1 to 15, 53, 56 to 58, 69.

## List (`/clientes`)

- Header: `h1` "Clientes", action "Novo cliente" (`UserRoundPlus`). In an agency, also "Revisar quem trouxe", and the record gains "Atendimento", "Cadastro repetido" and "Voltar ao meu valor": `phase-4-customer-ownership.md`; and "Pedidos" and "Pedir mudança": `phase-4-ownership-requests.md`; and "Avisos": `phase-4-owner-notices.md`.
- Search `busca`: label "Buscar por nome, WhatsApp ou e-mail"; with `customer:document`, "Buscar por nome, WhatsApp, e-mail ou CPF/CNPJ". **A complete CPF or CNPJ never goes to the URL:** it is searched and stays only in the field, so it does not remain in the browser history or in server logs.
- Filters: "Perfil" (`perfil`), "Etiqueta" (`etiqueta`), "Origem" (`origem`), with the same pattern as the board. With the referrals on, also "Indicações" (`indicou`): "Todos" or "Quem indicou alguém". While they are off the filter is not there, and an address that asks for it shows the list without it.

| | Layout |
|---|---|
| **≥ md** | `Table`: "Nome" (link), "WhatsApp" (the number is a link to the conversation, in a new tab, read "{número}, escrever no WhatsApp: {nome}" †; without a number, "Não informado"), "E-mail", "Perfis", "Etiquetas", "Primeiro contato" |
| **< md** | `<ul>` of cards: name (link), WhatsApp, profiles and up to 3 labels, then "+2" with hidden text "e mais 2 etiquetas"; the whole card is a target that opens the record, but for the number, which is its own 44 px link to the conversation, read as in the table; without a number, nothing |

By name, 20 per page, shared pagination. Loading: 10 rows. Empty: icon `Users`, "Nenhum cliente ainda", "Cadastre com nome e WhatsApp. O resto pode vir depois.", "Novo cliente". Error: "Não foi possível carregar seus clientes.".

**Who arrived from an agency** (`?chegada=pendentes`, from Início): each row has the badge "Chegou agora", with "Clientes que chegaram" and "Ver todos os clientes" above the list. Nobody left: "Você já avisou e conferiu todos.". "← Clientes" in the record goes back to the list with its filters.

## New customer (`FormSheet`, `?novo=1`)

- "Tipo": radios "Pessoa física" (default) / "Pessoa jurídica".
- "Nome" ("Nome da empresa" for a company), `InternationalPhoneField`. **Only these are required.**
- "Mais dados" (`aria-expanded`, closed): e-mail, profiles, source, labels, notes. Every field there is "(opcional)". Documents and address are filled in the record.
- Lost answer (none, or an error of the server): "Não deu para confirmar se o cliente foi cadastrado. Toque de novo em Salvar: se ele já estiver em Clientes, você verá o cadastro antes." †, and without any answer "… Verifique sua conexão e toque de novo em…" †. With the name of the button of each form that registers a customer. The list is read again, and the next try looks for a repeated customer again. Discarded meanwhile: "O envio de “Novo cliente” pode ter sido salvo. Confira em Clientes antes de repetir." † **Limit:** who then uses the record that was found gets it without the labels chosen in the form.
- "Salvar" → `PossibleMatches`; "Usar este cadastro" opens that record and creates nothing. Success goes to the new record, toast "Cliente cadastrado.".
- Errors: "Informe o nome.", "Informe um WhatsApp válido.", "Informe um e-mail válido, como nome@exemplo.com.".

## Record (`/clientes/{id}`)

**Top:** "← Clientes"; `h1` name; profiles and labels; then the notices that change what can be done with the contact (hold, arrival, erasure, repeated record); then the WhatsApp number with "Escrever no WhatsApp" (new tab) and "Ligar"; then "Novo negócio" (opens the board's sheet with the customer chosen) and "Registrar contato".

**Layout.** Follow-ups, "Negócios" and "Linha do tempo" are open blocks. Then "Abrir tudo"/"Fechar tudo", and everything else in closed rows: "Imóveis", "Locações", "Arquivos", "Indicações feitas", then the data, "Indicado por" and "Dados e privacidade". 360 px: one column in this order, with "Ir para". ≥ lg: the same order split in two, the data on the right (360 px). The button opens and closes both columns.

**Closed rows.** Each says what it has, never a number of a document (not even its end), a street or the text of a note: "Contato" "Telefone e e-mail", "Telefone" or "Falta o WhatsApp"; "Documentos pessoais" "CPF guardado" (CNPJ, RG) or "Nada informado"; "Sobre a pessoa" "Informado" or "Nada informado"; "Endereço" the district and the city; "Perfil e origem" the source, and "tem anotações"; "Imóveis" and "Arquivos" the count, "Locações" also how many are in force; "Indicado por" "Indicação registrada" or "Nada informado", never the name; "Indicações feitas" "2 indicações · 1 deu certo". Loading, a row says nothing; failing, "Não carregou" or "Não atualizou". Warnings on the closed row: "Mudado por outra pessoa" † (in place of the usual words), "Pedido em aberto" †, "Autorização sem comprovante" † and the file on its way or refused. A failure of an action opens its row. Closing "Documentos pessoais" hides a shown number again. "Abrir tudo" shows no number. `#documentos`, `#atendimento` and "Ir para" open the row and take the focus to it.

### Who arrived from an agency

First card of the record, "Este cliente chegou de uma imobiliária" and "Em {data}.". Rules in `../../conventions/customers-ownership.md`, "The card of who arrived".

- **Tell the customer:** the text, "Escrever no WhatsApp" (new tab), "Copiar texto" and "Já avisei", then "Avisado em {data}.". The text is signed by the owner of the account, also when somebody else opens the record. A person is called by the first name, a company by the whole one. **[confirmar]**, legal review: "Olá, {primeiro nome}! Aqui é {corretor}. Saí da imobiliária e continuo cuidando do seu atendimento. Os seus dados de cadastro agora estão comigo. Se quiser corrigir ou apagar algum dado, é só responder esta mensagem."
- **Check:** only what applies, and always the legal basis, because everybody arrives as "Procedimentos para contrato". "Já conferi" takes all of it away; the card stays with the day the customer was told.
- **Missing files:** their names with `customer:document`; the others read only "Um arquivo não foi encontrado." or "{n} arquivos não foram encontrados.".
- Marking needs `customer:write`. Loading or failing shows nothing: for who did not arrive the record is the same as always. In an agency nothing is asked.

### Data, one section per row, each with "Editar"

| Section | Fields |
|---|---|
| "Contato" | name, WhatsApp, e-mail. "Escrever no WhatsApp" and "Ligar" are at the top of the record, with the name of the customer in the accessible name. Nothing is recorded by itself |
| "Documentos pessoais" | CPF or CNPJ, "RG", "Órgão emissor" |
| "Sobre a pessoa" | "Nascimento" with age ("12/03/1985 · 41 anos"), "Estado civil", "Profissão". Not shown for a company |
| "Endereço" | CEP, street, number, complement, district, city, UF (`StateField` and `CityField`, `phase-2-shared.md`) |
| "Perfil e origem" | profiles, labels, "Primeiro contato em", "Base legal", "Referência importada" (read only, when filled), "Anotações" |

- "Sobre a pessoa" and "Endereço" without any data say only "Nada informado." †, with the same "Editar". With one field filled, each of the others says "Não informado". The notice of what somebody else changed stays above. "Documentos pessoais" always shows each field, because each has its own state.
- "Estado civil": "Solteiro(a)", "Casado(a)", "União estável", "Divorciado(a)", "Separado(a)", "Viúvo(a)".
- "Base legal", with help "Por que você pode guardar estes dados (LGPD).": "Consentimento", "Procedimentos para contrato", "Interesse legítimo". Below the value, one line for each submission of the site, newest first, with "Carregar mais":
  - with proof: "Autorização pelo site em {data}, na página {endereço}.", or only the date without a page. The address is text, never a link;
  - without proof (`consent_version` null): "**Autorização sem comprovante** · envio do site em {data}" and "Não conseguimos comprovar qual texto esta pessoa viu. Use os dados desse envio só para responder ao que ela pediu.";
  - no submission: nothing. A failure: "Não foi possível carregar os envios do site." and "Tentar novamente". The name of the form is never shown.
- Age is never typed. Birth date in the future: "Informe uma data que já passou.".
- All sections share the version of the customer; each sends only its own fields.

**Sensitive data.** `SensitiveField`, as in the profile: "•••.•••.•••-12", "Mostrar" and "Alterar", only with `customer:document`. Text: "Cada consulta fica registrada na auditoria.". A value that is shown stays until the person hides it or leaves the page. 429: "Você consultou muitos documentos. Tente de novo em {N} minutos.". Without the permission: the masked value and "Você não tem acesso aos documentos.".

**CPF or CNPJ already registered** (422): on the field, "Este documento já está em outro cadastro: {nome}." with a link to the record and, for owner and admin, "Unir cadastros". This does not break the rule of never revealing existence: it is the person's own workspace.

### Negócios

Rows: property, stage, role of this person, value, date. Link to the card. Empty: "Nenhum negócio ainda." + "Novo negócio".

### Follow-ups

Open ones as in `phase-2-agenda.md`, with "Novo follow-up" and, with `VISITS_ENABLED`, "Marcar visita" (`../visits.md`).

### Linha do tempo

`Timeline` of the customer and of their deals; entries of a deal carry the link "{imóvel ou negócio}". At first only the last three contacts registered by hand ("Nenhum contato registrado ainda." † when there is none); "Ver tudo" † shows the whole timeline in place, and "Ver só os últimos" † goes back.

### Arquivos (only with `customer:document`)

- `<ul>`: kind, file name, size, date, and the deal it belongs to. Buttons "Abrir" and "Remover", with the file's name in the accessible name.
- **`DocumentUpload`:** "Tipo do documento" (`native-select`, the kinds of C56), then "Escolher arquivo". Text, also read with the button: "Escolha o tipo e depois o arquivo: o envio começa na hora. PDF, JPG, PNG ou WebP, até 20 MB." †. One file at a time. "Enviando… {N}%" with `<progress>` and "Cancelar envio"; progress is announced only at the start and at the end.
- **Preview** (asked by Luan, 2026-12-26): the button is in a frame with a small sheet on its left. It starts with an icon; after the choice it shows the first page of the PDF or the photo, with the name and the size beside it, also while it is sent and after. Drawn in the device from the file just chosen, so it is no opening for the audit. A PDF that cannot be drawn in 10 seconds (password, damaged, blank, or a scan in CCITT, JPEG 2000 or JBIG2, also with text over it), one that passes the memory limits (as a plan with more than some 100 thousand strokes), a PDF in a browser that cannot draw outside the page (`OffscreenCanvas`), and a photo of more than 25 million points, keep the icon, and the sending does not depend on it. "Cancelar envio" and a refused file take it away. The same in a deal, a property and a rental. The memory limits were not measured on an iPhone.
- **Preview of the saved files:** each line of the list has the same small sheet on its left, in a customer, a deal, a property and a rental. It is asked for only with the block open and the line on the screen, two at a time and one drawn at a time, for 3 seconds at most. Each file is asked for once while the page is open: closing and opening the block does not ask again, and neither does a failure. Coming back to a page left before the file arrived does. Past the limit of 300 per person per hour, or when it cannot be drawn, the icon stays, with no error. Nothing is kept in the device. Each one is in the audit, as "Viu a prévia" †; a file that was opened is "Abriu" †, and a CPF, RG or registry number that was shown is still "Consultou". The files of an export, of a request to erase and of an authorization to advertise have no preview.
- Errors: "Este arquivo não é PDF, JPG, PNG ou WebP.", "Fotos HEIC ainda não são aceitas. Envie o documento em PDF, ou a foto em JPG. No iPhone, o app Notas escaneia em PDF." †, "O arquivo passa de 20 MB. Envie uma versão menor." †, "O envio falhou. Tente de novo.", "Já são 50 arquivos aqui. Remova algum antes de enviar outro.". Without an answer, or with a 5xx, it may have arrived: "Não deu para confirmar se o arquivo foi enviado. Confira a lista antes de repetir." †, and with no answer at all "Verifique sua conexão e confira a lista antes de repetir." †, at once; the list is read again behind it, or when the network is back. A 404 says "O arquivo não foi enviado. Não encontramos o registro onde ele ficaria: pode ter saído da sua lista." †, true for a record that was removed and for one that is not of this person any more, and the record is read again: when it is gone the page says so, and that sentence stays as a notice. The files of a deal, a property and a rental do the same. And a busy server says its own message, because it answers before it reads the file. **Three limits:** "Cancelar envio" with everything already sent may leave the file saved, and the list then shows it; and when the server was still saving as the connection fell, the first reading may come without the file; and when the time of a sending (`FILE_UPLOAD_SECONDS`) ends in the instant when the file is being saved, the API refuses it and the file may be there, so the list is worth a look before repeating. The page scrolls to the error, and the same one again is announced again. In the file field of a form, a refused file that would take the place of another says so: "{arquivo} não entrou, e o arquivo de antes continua." †, before the reason.
- **"Abrir"** asks for the link and opens it in a new tab. The tab must open in the click itself, before the request, or mobile Safari blocks it; if the request fails, the tab closes and a toast says "Não foi possível abrir o arquivo.". The link is never kept or shown. Text: "Cada abertura e cada prévia ficam registradas na auditoria." †.
- "Remover": `ConfirmDialog` "Remover este arquivo?", "Ele será apagado de vez.".
- Empty: "Nenhum arquivo.". Error: only in this block.

### O que procura †

`../property-match.md`. Two rows, only with `property_match_enabled` in `/api/me` and `property:read`. Every text here is new and waits for Luan.

**"O que procura"**, after "Perfil e origem":

- Closed: "Preenchido" † or "Nada informado" †, never what was filled.
- `Values` with only what is filled: "Quer" ("Comprar", "Alugar"), "Cidade" ("São Paulo, SP"), "Bairros", "Tipos de imóvel", "Quartos" ("2 ou mais"), "Preço" ("De R$ 300.000,00 a R$ 500.000,00", "A partir de …", "Até …"; with "Alugar", "por mês"). Empty: "Nada informado." + "Preencher o que procura". Filled: "Editar o que procura".
- **Sheet "O que procura":** "Preencha só o que o cliente disse. Tudo é opcional." Then "O cliente quer" ("Comprar", "Alugar", "Não sei ainda"), "Cidade", "Estado", "Bairros" (tags, up to 10, "Digite um bairro e toque em Adicionar. Escreva o bairro como está no imóvel." †), "Tipos de imóvel" (17 checkboxes, in the groups of the properties, in a closed row that says the chosen ones or "Nada ainda", and is open from the start when there is any), "Quartos" ("Tanto faz", "1 ou mais" to "5 ou mais"), "Preço de", "Preço até". For "Alugar", under the prices: "Só o aluguel, sem condomínio e IPTU."
- Errors: "Escolha comprar ou alugar para usar o preço.", "Escolha o estado da cidade.", "Escolha a cidade.", "Escolha a cidade dos bairros.", "O preço final deve ser igual ou maior que o inicial.", "Informe um valor maior que zero." †, "Escolha de 1 a 5 quartos." †, "Escolha até 10 bairros." †. 409: the shared one, with what was typed kept. Toast "O que procura foi salvo."

**"Imóveis que combinam"**, first of the closed rows on the left:

- Each line: title (link), code, price, place, and the reasons in one list: "À venda" or "Para alugar", "Cidade: São Paulo", "Bairro: Moema", "Apartamento", "3 quartos", "Preço dentro do que procura". 10 at a time, "Carregar mais".
- Nothing filled, or only comprar or alugar: "Preencha o que o cliente procura para ver os imóveis que combinam." None: "Nenhum imóvel disponível combina com o que ele procura."
- Always, with something filled: "Só imóveis disponíveis. Imóvel sem preço ou sem quartos informados não aparece quando a busca pede isso."
- The Imobflix sends nothing to the customer: "O Imobflix não avisa o cliente."

### Indicado por and Indicações feitas

R1a of `../referral-and-reviews.md`, criteria 1 to 14. Both rows are there only when the server says `has_referrals`, that is, with `REFERRALS_ENABLED`.

**"Indicado por"**, last of the data:

- "Quem indicou" (link to the record), "Situação" ("Recebida", "Em andamento", "Deu certo", "Não avançou", "Não válida", always with an icon), "Por que não vale" when marked by hand, "Observação" when there is one, and "Registrada em {data}, às {hora}, por {nome}.".
- When it applies: "Este cliente já estava cadastrado em {data}." and "Indicação de mais de 12 meses. Confira se ainda vale.".
- Always, once: "Só para o seu controle. O Imobflix não avisa quem indicou e não calcula pagamento.".
- Who does not see the record of the referrer reads only "Indicação registrada", with no button.
- A referrer whose record no longer opens is text, not a link; then the only change is another person.

| Button | Sheet |
|---|---|
| "Registrar quem indicou" (none yet) | "Indicado por": `ContactSearch`, with "É este cliente" on the customer of the page, and "Cadastrar novo cliente" (name, WhatsApp, who brought them in an agency, `PossibleMatches`); "Observação (opcional)", 500 characters; "Salvar" |
| "Editar indicação", or "Trocar quem indicou" when the record does not open | the same, with the person chosen. Another person asks for "Motivo da troca" and the button says "Trocar quem indicou": the reason is the confirmation. "Registrada em" keeps the first date, "Não válida" is cleared, and the history records the change |
| "Marcar como não válida" / "Voltar a valer" | what happens, "Motivo" (only to mark) and the button |
| "Remover indicação" | "O histórico do cliente guarda quem removeu e quando, sem o nome de quem indicou.", "Motivo" and the button |

- Errors: "Escolha um cliente ou cadastre um novo.", "Conte o motivo da troca.", "Conte o motivo.". A person registered in this sheet whose referral was not saved stays chosen, with "Este cadastro já está em Clientes. Falta salvar a indicação.", so another try does not register them twice.
- Toasts: "Indicação salva.", "Indicação removida.", "Indicação marcada como não válida.", "A indicação voltou a valer.".
- "Linha do tempo": "Quem indicou este cliente mudou" and "Indicação removida", without names or the reason.

**"Indicações feitas"**, after "Arquivos": "{n} indicações · {n} deram certo", then the name (link), the date and the state, newest first, with "Carregar mais". None: "Nenhuma indicação para mostrar.", which does not say that there are others the reader does not see.

**"Imóveis indicados"** †, right after it, only for who reads properties: the same counts and list, with the code and the title of the property (link). None: "Nenhum imóvel indicado para mostrar." †.

**On the property,** the row "Indicado por" comes after "Proprietários", with the same sheet and texts (criterion 9 of the same document). What changes:

- When it applies: "Este imóvel já estava cadastrado em {data}." †.
- "O histórico do imóvel guarda quem trocou e quando, sem os nomes." †, "O histórico do imóvel guarda quem removeu e quando, sem o nome de quem indicou." † and, going back to valid, "A situação volta a vir do imóvel, e o motivo de não valer é apagado." †.
- Refused: "Esta pessoa é proprietária do imóvel. Escolha outra." † under the search, and "Este cliente é quem indicou o imóvel. Remova a indicação antes." † in "Adicionar proprietário".
- "Remover indicação" has no "Motivo" when who referred is "Pessoa removida".
- Who may not change the owners reads it without the buttons.
- "Histórico": "Indicação" † in the list of what changed, and "Motivo: {texto}" † below.

### Dados e privacidade

Last row, for everyone, with "Unir com outro cadastro", "Exportar dados" and "Anonimizar" for owner and admin (`phase-2-privacy.md`), and "Remover cliente" for everyone who can edit.

**Remover cliente:** `ConfirmDialog` "Remover {nome}?", "O cadastro sai das listas, e dá para restaurar em Clientes removidos. Os follow-ups deste cliente saem da Agenda. † Os dados continuam guardados. Quem tem negócios ou arquivos não pode ser removido.", then for owner and admin "Para apagar de vez, use Anonimizar, aqui na ficha ou depois em Clientes removidos." ("Pedir para apagar" in place of "Anonimizar" when another person brought the customer) and for the others "Só o titular e os administradores podem apagar de vez.", and "só o titular e os administradores podem restaurar" in the first sentence. 409: the reason the API gives, such as "Este cliente tem negócios ou arquivos, e o cadastro precisa ficar. Se ele está repetido, o titular ou um administrador pode unir os cadastros." † or "Este cliente foi trazido por outra pessoa. Só ela pode remover." One text for both cases, so it does not tell someone without access that there are files.

## States

Loading: header and section skeletons. 404: shared. The main request failing: "Não foi possível carregar este cliente."; deals, follow-ups, timeline and files fail on their own. A block that was on screen and could not be read again stays, with "Não foi possível atualizar." and "Tentar novamente" above it.

## Keyboard and screen readers

Same as the open card. In the list, the name is the only link of each row. After removing a file, focus goes to the next one, or to the heading of the section.
